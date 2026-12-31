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

import com.caoccao.swc4j.ast.expr.Swc4jAstClassExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstNewExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsTypeParam;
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
import com.caoccao.swc4j.compiler.jdk17.ast.utils.ClassExprUtils;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.HeritageUtils;
import com.caoccao.swc4j.compiler.memory.JavaTypeInfo;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.lang.reflect.Modifier;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;

/**
 * Generates bytecode for constructor calls (new expressions).
 */
public final class NewExpressionProcessor extends BaseAstProcessor<Swc4jAstNewExpr> {
    /**
     * Constructs a new NewExpressionProcessor.
     *
     * @param compiler the bytecode compiler instance
     */
    public NewExpressionProcessor(ByteCodeCompiler compiler) {
        super(compiler);
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstNewExpr newExpr,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        Swc4jAstClassExpr classExpr = AstUtils.extractClassExpr(newExpr.getCallee());
        if (classExpr != null) {
            ClassExprUtils.ensureClassGenerated(compiler, classExpr);
        }
        String internalName = getInternalName(newExpr);
        if (isAbstract(classExpr, internalName)) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), newExpr,
                    "Cannot create an instance of the abstract class " + internalName.replace('/', '.'));
        }
        List<Argument> args = CallUtils.inferArguments(
                compiler, newExpr.getArgs().orElse(List.of()), "constructor calls");
        MemberResolver.ResolvedMethod constructor =
                CallUtils.findConstructor(compiler, newExpr, internalName, args, false);
        code.newInstance(classWriter.getConstantPool().addClass(internalName));
        code.dup();
        CallUtils.generateCall(compiler, code, classWriter, newExpr, args, constructor,
                compiler.getMemberResolver().getConstructorTypeArguments(inferElementType(newExpr), internalName));
    }

    /**
     * Get the class that an expression creates.
     *
     * @param newExpr the new expression
     * @return the internal name of the class
     * @throws Swc4jByteCodeCompilerException if there is no such class
     */
    public String getInternalName(Swc4jAstNewExpr newExpr) throws Swc4jByteCodeCompilerException {
        ISwc4jAstExpr callee = newExpr.getCallee();
        Swc4jAstClassExpr classExpr = AstUtils.extractClassExpr(callee);
        if (classExpr != null) {
            return ClassExprUtils.prepareClassExpr(compiler, classExpr).getInternalName();
        }
        String qualifiedName = AstUtils.extractQualifiedName(callee);
        if (qualifiedName == null) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), newExpr,
                    "Only simple class names, qualified names, or class expressions supported in new expressions");
        }
        return compiler.getTypeResolver().resolveClass(newExpr, qualifiedName).getInternalName();
    }

    /**
     * Infer the type of the new instance. The type arguments that the expression does not have come from the arguments.
     *
     * @param newExpr the new expression
     * @return the type
     * @throws Swc4jByteCodeCompilerException the swc4j byte code compiler exception
     */
    public GenericTypeInfo.ElementType inferElementType(Swc4jAstNewExpr newExpr) throws Swc4jByteCodeCompilerException {
        String internalName = getInternalName(newExpr);
        String type = "L" + internalName + ";";
        JavaTypeInfo typeInfo =
                compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(internalName);
        boolean isDeclared = typeInfo != null && typeInfo.isDeclaredInTypeScript();
        List<GenericTypeInfo.ElementType> typeArguments = new ArrayList<>();
        if (newExpr.getTypeArgs().isPresent()) {
            if (typeInfo != null) {
                HeritageUtils.checkTypeArguments(compiler, newExpr, typeInfo, newExpr.getTypeArgs().get().getParams());
            }
            typeArguments.addAll(HeritageUtils.complete(compiler, newExpr, typeInfo,
                    compiler.getTypeResolver().toTypeArguments(newExpr.getTypeArgs())));
        } else if (isDeclared && !typeInfo.getTypeParams().isEmpty()) {
            List<Argument> args = CallUtils.inferArguments(
                    compiler, newExpr.getArgs().orElse(List.of()), "constructor calls");
            MemberResolver.ResolvedMethod constructor =
                    CallUtils.findConstructor(compiler, newExpr, internalName, args, false);
            // Keep the subclass variables in inherited constructor parameter types until the call supplies them.
            for (Swc4jAstTsTypeParam typeParam : typeInfo.getTypeParams()) {
                typeArguments.add(new GenericTypeInfo.ElementType(
                        ConstantJavaType.LJAVA_LANG_OBJECT, GenericTypeInfo.ofVariable(typeParam, () -> null)));
            }
            var receiver = new GenericTypeInfo.ElementType(type, GenericTypeInfo.ofClass(typeArguments));
            Map<Object, GenericTypeInfo.ElementType> inherited =
                    compiler.getMemberResolver().getConstructorTypeArguments(receiver, internalName);
            Map<Object, GenericTypeInfo.ElementType> types = CallUtils.inferTypeArguments(
                    compiler, typeInfo.getTypeParams(), constructor.methodInfo(), args, inherited);
            typeArguments.replaceAll(argument -> argument.substitute(types));
        }
        if (isDeclared && !typeArguments.isEmpty()) {
            var receiver = new GenericTypeInfo.ElementType(type, GenericTypeInfo.ofClass(typeArguments));
            HeritageUtils.checkBounds(compiler, typeInfo.getTypeParams(),
                    compiler.getMemberResolver().getTypeArguments(receiver, internalName));
        }
        // The values of a Java class have the methods of Java
        return new GenericTypeInfo.ElementType(
                type, isDeclared && typeArguments.isEmpty() ? null : GenericTypeInfo.ofClass(typeArguments));
    }

    private boolean isAbstract(Swc4jAstClassExpr classExpr, String internalName) {
        if (classExpr != null) {
            return classExpr.getClazz().isAbstract();
        }
        JavaTypeInfo typeInfo =
                compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(internalName);
        if (typeInfo != null && typeInfo.isDeclaredInTypeScript()) {
            return typeInfo.isAbstract() || typeInfo.isInterface();
        }
        Class<?> clazz = compiler.getMemory().getClassResolver().resolveOrNull(internalName.replace('/', '.'));
        return clazz != null && Modifier.isAbstract(clazz.getModifiers());
    }
}
