/*
 * Copyright (c) 2026-2027. caoccao.com Sam Cao
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package com.caoccao.swc4j.compiler.jdk17.ast.expr;

import com.caoccao.swc4j.ast.clazz.Swc4jAstPrivateName;
import com.caoccao.swc4j.ast.expr.Swc4jAstIdent;
import com.caoccao.swc4j.ast.expr.Swc4jAstMemberExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstTaggedTpl;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.miscs.Swc4jAstTplElement;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.Argument;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.MemberResolver;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.AstUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CallUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.CodeGeneratorUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ValueLocation;
import com.caoccao.swc4j.compiler.memory.MethodInfo;
import com.caoccao.swc4j.compiler.utils.ScoreUtils;
import com.caoccao.swc4j.compiler.utils.TypeConversionUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.util.ArrayList;
import java.util.List;

/**
 * Generator for tagged template literals.
 * <p>
 * Compiles tagged templates (e.g., {@code tag`Hello ${name}!`}) to method calls
 * where the tag function receives a String[] of template strings followed by
 * the interpolated expression values as individual arguments.
 * <p>
 * {@code this.tag`Hello ${name}!`} compiles to {@code this.tag($tpl$0, name)}
 * where {@code $tpl$0} is a cached static final String[] field initialized in {@code <clinit>}.
 * <p>
 * Template caching improves performance by creating the quasis String[] once at class
 * load time instead of on every method invocation. Identical quasis arrays within the
 * same class are deduplicated to share the same cached field.
 */
public final class TaggedTemplateLiteralProcessor extends BaseAstProcessor<Swc4jAstTaggedTpl> {
    private static final String TEMPLATE_STRINGS_ARRAY =
            ConstantJavaType.LCOM_CAOCCAO_SWC4J_COMPILER_JDK17_AST_UTILS_TEMPLATE_STRINGS_ARRAY;

    /**
     * Constructs a new TaggedTemplateLiteralProcessor.
     *
     * @param compiler the bytecode compiler instance
     */
    public TaggedTemplateLiteralProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    /**
     * Find the tag function, whose first parameter takes the strings of the template.
     */
    private MemberResolver.ResolvedMethod findTagFunction(Swc4jAstTaggedTpl taggedTpl) throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr tag = taggedTpl.getTag();
        List<Argument> args = new ArrayList<>();
        args.add(Argument.ofType(TEMPLATE_STRINGS_ARRAY));
        for (ISwc4jAstExpr expr : taggedTpl.getTpl().getExprs()) {
            args.add(CallUtils.inferArgument(compiler, expr));
        }
        String name;
        if (tag instanceof Swc4jAstMemberExpr memberExpr) {
            name = compiler.getTypeResolver().extractMemberExprPropName(memberExpr);
        } else if (tag instanceof Swc4jAstIdent ident) {
            name = ident.getSym();
        } else {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), taggedTpl,
                    "The tag of a template has to be a function or a method: " + AstUtils.getSourceText(compiler, tag));
        }
        for (String stringsType : List.of(TEMPLATE_STRINGS_ARRAY, ConstantJavaType.ARRAY_LJAVA_LANG_STRING)) {
            args.set(0, Argument.ofType(stringsType));
            MemberResolver.ResolvedMethod method;
            if (tag instanceof Swc4jAstMemberExpr memberExpr) {
                String receiverType = ValueLocation.getClassReference(compiler, memberExpr.getObj()) != null
                        ? null : compiler.getTypeResolver().inferTypeFromExpr(memberExpr.getObj());
                String memberName = memberExpr.getProp() instanceof Swc4jAstPrivateName
                        ? MemberResolver.getPrivateName(name) : name;
                method = compiler.getMemberResolver().findMethod(
                        taggedTpl, getOwner(taggedTpl, memberExpr), memberName, args, receiverType);
            } else {
                method = CallUtils.findFunction(compiler, taggedTpl, name, args);
            }
            if (method != null && stringsType.equals(
                    ScoreUtils.parseParameterDescriptors(method.methodInfo().descriptor()).get(0))) {
                return method;
            }
        }
        throw new Swc4jByteCodeCompilerException(getSourceCode(), taggedTpl,
                "Tag function not found: " + name + " with argument types " + args);
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstTaggedTpl taggedTpl,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        List<ISwc4jAstExpr> exprs = taggedTpl.getTpl().getExprs();
        MemberResolver.ResolvedMethod method = findTagFunction(taggedTpl);
        MethodInfo methodInfo = method.methodInfo();
        if (!methodInfo.isStatic()) {
            Swc4jAstMemberExpr memberExpr = (Swc4jAstMemberExpr) taggedTpl.getTag();
            if (ValueLocation.getClassReference(compiler, memberExpr.getObj()) != null) {
                throw new Swc4jByteCodeCompilerException(getSourceCode(), taggedTpl,
                        "Tag function is not static: " + methodInfo.methodName());
            }
            compiler.getExpressionProcessor().generateValue(code, classWriter, memberExpr.getObj(), null);
        }
        List<String> paramTypes = ScoreUtils.parseParameterDescriptors(methodInfo.descriptor());
        boolean isRaw = TEMPLATE_STRINGS_ARRAY.equals(paramTypes.get(0));
        // The class around the template has the fields, also if the template is in an arrow function
        code.getstatic(cp.addFieldRef(
                compiler.getMemory().getCompilationContext().getLexicalClassInternalName(),
                registerQuasisInCache(taggedTpl.getTpl().getQuasis()) + (isRaw ? "$raw" : ""),
                paramTypes.get(0)));
        int fixedCount = paramTypes.size() - (methodInfo.isVarArgs() ? 2 : 1);
        for (int i = 0; i < fixedCount; i++) {
            compiler.getExpressionProcessor().generateValue(code, classWriter, exprs.get(i), paramTypes.get(i + 1));
        }
        if (methodInfo.isVarArgs()) {
            CodeGeneratorUtils.generateVarargsArray(compiler, code, classWriter,
                    exprs, fixedCount,
                    TypeConversionUtils.getArrayElementType(paramTypes.get(paramTypes.size() - 1)));
        }
        CallUtils.generateInvocation(compiler, code, classWriter, taggedTpl, method);
    }

    private String getOwner(Swc4jAstTaggedTpl taggedTpl, Swc4jAstMemberExpr memberExpr) throws Swc4jByteCodeCompilerException {
        String classInternalName = ValueLocation.getClassReference(compiler, memberExpr.getObj());
        if (classInternalName != null) {
            return classInternalName;
        }
        String objType = compiler.getTypeResolver().inferTypeFromExpr(memberExpr.getObj());
        if (!TypeConversionUtils.isObjectDescriptor(objType)) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), taggedTpl,
                    "Cannot infer object type for tagged template tag: " + objType);
        }
        return TypeConversionUtils.descriptorToInternalName(objType);
    }

    /**
     * Infer the type of a tagged template, which is the result of the tag function.
     *
     * @param taggedTpl the tagged template
     * @return the type
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public GenericTypeInfo.ElementType inferElementType(Swc4jAstTaggedTpl taggedTpl)
            throws Swc4jByteCodeCompilerException {
        return findTagFunction(taggedTpl).methodInfo().getReturnElementType();
    }

    /**
     * Extract cooked and raw strings from quasis and register in the cache.
     *
     * @param quasis the list of template quasis elements
     * @return the cache field name
     */
    private String registerQuasisInCache(List<Swc4jAstTplElement> quasis) {
        // Extract cooked and raw strings
        List<String> cookedStrings = new ArrayList<>(quasis.size());
        List<String> rawStrings = new ArrayList<>(quasis.size());
        for (Swc4jAstTplElement quasi : quasis) {
            cookedStrings.add(quasi.getCooked().orElse(quasi.getRaw()));
            rawStrings.add(quasi.getRaw());
        }

        // Get or create cached field in the current scope
        return compiler.getMemory().getScopedTemplateCacheRegistry()
                .getOrCreateCache(cookedStrings, rawStrings);
    }
}
