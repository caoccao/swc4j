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

package com.caoccao.swc4j.compiler.jdk17.ast.clazz;

import com.caoccao.swc4j.ast.clazz.*;
import com.caoccao.swc4j.ast.expr.Swc4jAstCallExpr;
import com.caoccao.swc4j.ast.expr.Swc4jAstThisExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstClassMember;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstParamOrTsParamProp;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstPat;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstClassDecl;
import com.caoccao.swc4j.ast.stmt.Swc4jAstExprStmt;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsExprWithTypeArgs;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsParamProp;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.BindingAnalyzer;
import com.caoccao.swc4j.compiler.jdk17.LocalVariable;
import com.caoccao.swc4j.compiler.jdk17.MemberResolver;
import com.caoccao.swc4j.compiler.jdk17.ReturnTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.TypeParameterScope;
import com.caoccao.swc4j.compiler.jdk17.ast.BaseAstProcessor;
import com.caoccao.swc4j.compiler.jdk17.ast.utils.*;
import com.caoccao.swc4j.compiler.memory.*;
import com.caoccao.swc4j.compiler.utils.ScoreUtils;
import com.caoccao.swc4j.exceptions.Swc4jByteCodeCompilerException;

import java.io.IOException;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Set;

/**
 * Processes class definitions, generating bytecode for class files.
 */
public final class ClassProcessor extends BaseAstProcessor<Swc4jAstClass> {
    private static final int ACC_PRIVATE_STATIC_FINAL_SYNTHETIC = 0x101A;
    private static final int ACC_PRIVATE_STATIC_SYNTHETIC = 0x100A;
    private static final String METHOD_CLASS_INIT = "<clinit>";
    private static final String TEMPLATE_STRINGS_ARRAY =
            ConstantJavaType.LCOM_CAOCCAO_SWC4J_COMPILER_JDK17_AST_UTILS_TEMPLATE_STRINGS_ARRAY;
    private final BridgeMethodProcessor bridgeMethodProcessor;

    /**
     * Constructs a new ClassProcessor.
     *
     * @param compiler the bytecode compiler instance
     */
    public ClassProcessor(ByteCodeCompiler compiler) {
        super(compiler);
        bridgeMethodProcessor = new BridgeMethodProcessor(compiler);
    }

    private static int findConstructorCall(List<ISwc4jAstStmt> stmts) {
        for (int i = 0; i < stmts.size(); i++) {
            if (getConstructorCallee(stmts.get(i)) != null) {
                return i;
            }
        }
        return -1;
    }

    private static void generateStringArray(CodeBuilder code, ClassWriter classWriter, List<String> strings) {
        var cp = classWriter.getConstantPool();
        CodeGeneratorUtils.loadInt(code, classWriter, strings.size());
        CodeGeneratorUtils.newArray(code, classWriter, ConstantJavaType.LJAVA_LANG_STRING);
        for (int i = 0; i < strings.size(); i++) {
            code.dup();
            CodeGeneratorUtils.loadInt(code, classWriter, i);
            code.ldc(cp.addString(strings.get(i)));
            code.aastore();
        }
    }

    private static ISwc4jAst getConstructorCallee(ISwc4jAstStmt stmt) {
        return stmt instanceof Swc4jAstExprStmt exprStmt
                && AstUtils.stripParentheses(exprStmt.getExpr()) instanceof Swc4jAstCallExpr callExpr
                && (callExpr.getCallee() instanceof Swc4jAstSuper || (ISwc4jAst) callExpr.getCallee() instanceof Swc4jAstThisExpr)
                ? callExpr.getCallee() : null;
    }

    private static FieldInfo getDeclaredField(ISwc4jAstClassMember member, JavaTypeInfo typeInfo) {
        if (member instanceof Swc4jAstClassProp classProp) {
            return typeInfo.getField(CodeGeneratorUtils.getMethodName(classProp.getKey()));
        }
        return member instanceof Swc4jAstPrivateProp privateProp
                ? typeInfo.getField(MemberResolver.getPrivateName(privateProp.getKey().getName())) : null;
    }

    private static int getFieldRef(ClassWriter classWriter, FieldInfo fieldInfo) {
        return classWriter.getConstantPool().addFieldRef(
                classWriter.getClassName(), fieldInfo.name(), fieldInfo.descriptor());
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstClass clazz,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        String currentPackage = compiler.getMemory().getScopedPackage().getCurrentPackage();
        String className = clazz.getParent(Swc4jAstClassDecl.class).orElseThrow(() ->
                new Swc4jByteCodeCompilerException(getSourceCode(), clazz,
                        "Failed to find parent class declaration")).getIdent().getSym();
        String fullClassName = currentPackage.isEmpty() ? className : currentPackage + "." + className;
        String internalName = fullClassName.replace('.', '/');
        JavaTypeInfo typeInfo = compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(internalName);
        ClassWriter innerClassWriter = new ClassWriter(internalName, ClassHierarchyUtils.getSuperClass(compiler, internalName));
        for (Swc4jAstTsExprWithTypeArgs exprWithTypeArgs : clazz.getImplements()) {
            String interfaceName = getInterfaceName(exprWithTypeArgs.getExpr());
            if (interfaceName != null) {
                innerClassWriter.addInterface(interfaceName);
            }
        }
        if (clazz.isAbstract()) {
            innerClassWriter.setAccessFlags(0x0421); // ACC_PUBLIC | ACC_SUPER | ACC_ABSTRACT
        }
        CompilationContext context = compiler.getMemory().getCompilationContext();
        ScopedTemplateCacheRegistry templateCacheRegistry = compiler.getMemory().getScopedTemplateCacheRegistry();
        TypeParameterScope typeParameterScope = clazz.getTypeParams().map(TypeParameterScope::fromDecl).orElse(null);
        context.pushClass(internalName);
        templateCacheRegistry.enterScope();
        context.pushTypeParameterScope(typeParameterScope);
        try {
            generateFields(innerClassWriter, typeInfo);
            generateConstructors(innerClassWriter, clazz, typeInfo);
            for (ISwc4jAstClassMember member : clazz.getBody()) {
                if (member instanceof Swc4jAstClassMethod classMethod) {
                    compiler.getClassMethodProcessor().generate(null, innerClassWriter, classMethod, null);
                } else if (member instanceof Swc4jAstPrivateMethod privateMethod) {
                    compiler.getPrivateMethodProcessor().generate(null, innerClassWriter, privateMethod, null);
                }
            }
            bridgeMethodProcessor.generate(innerClassWriter, clazz, typeInfo);
            generateStaticInitializer(innerClassWriter, clazz, typeInfo);
            compiler.getMemory().getByteCodeMap().put(fullClassName, innerClassWriter.toByteArray());
        } catch (IOException | IllegalStateException e) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), clazz,
                    "Failed to generate bytecode for class " + fullClassName + ": " + e.getMessage(), e);
        } finally {
            templateCacheRegistry.exitScope();
            if (typeParameterScope != null && !typeParameterScope.isEmpty()) {
                context.popTypeParameterScope();
            }
            context.popClass();
        }
    }

    private void generateConstructor(
            ClassWriter classWriter,
            Swc4jAstConstructor constructor,
            JavaTypeInfo typeInfo,
            List<FieldInfo> initializedFields,
            Set<String> declaredDescriptors) throws Swc4jByteCodeCompilerException {
        Swc4jAstFunctionBody functionBody = constructor.getBody().get();
        List<ISwc4jAstPat> pats = getConstructorPats(constructor);
        compiler.getMemory().resetCompilationContext(false);
        CompilationContext context = compiler.getMemory().getCompilationContext();
        context.setSharedDeclarations(BindingAnalyzer.findSharedDeclarations(pats, functionBody));
        CodeBuilder code = MethodGenerationUtils.createCodeBuilder(compiler, classWriter);
        List<ParameterProperty> parameterProperties = new ArrayList<>();
        for (int i = 0; i < pats.size(); i++) {
            String type = compiler.getTypeResolver().extractParameterType(pats.get(i));
            int slot = compiler.getVariableAnalyzer().analyzeParameter(pats.get(i), type);
            if (constructor.getParams().get(i) instanceof Swc4jAstTsParamProp tsParamProp) {
                String name = compiler.getTypeResolver().extractParameterName(pats.get(i));
                if (name == null || name.isEmpty()) {
                    throw new Swc4jByteCodeCompilerException(getSourceCode(), tsParamProp,
                            "Unsupported constructor parameter property pattern");
                }
                parameterProperties.add(new ParameterProperty(typeInfo.getField(name), slot, type));
            }
        }
        for (ISwc4jAstPat pat : pats) {
            MethodGenerationUtils.wrapParameter(compiler, code, classWriter, pat);
        }
        compiler.getVariableAnalyzer().analyzeVariableDeclarations(functionBody);
        for (LocalVariable localVariable : context.getLocalVariableTable().getHoistedVariables()) {
            VariableUtils.storeDefaultValue(code, classWriter, localVariable);
        }
        ReturnTypeInfo returnTypeInfo = getVoidTypeInfo(constructor);
        List<ISwc4jAstStmt> stmts = functionBody.getStmts();
        int callIndex = findConstructorCall(stmts);
        if (callIndex < 0) {
            generateSuperCall(code, classWriter, constructor);
        } else {
            compiler.getStatementProcessor().generate(code, classWriter, stmts.subList(0, callIndex + 1), returnTypeInfo);
        }
        for (ParameterProperty parameterProperty : parameterProperties) {
            FieldInfo fieldInfo = parameterProperty.fieldInfo();
            code.aload(0);
            CodeGeneratorUtils.loadParameter(code, parameterProperty.slot(), parameterProperty.type());
            ValueConversionUtils.convert(compiler, code, classWriter, constructor,
                    parameterProperty.type(), fieldInfo.descriptor());
            code.putfield(getFieldRef(classWriter, fieldInfo));
        }
        if (callIndex < 0 || !(getConstructorCallee(stmts.get(callIndex)) instanceof Swc4jAstThisExpr)) {
            // Another constructor of the class initializes the fields
            generateFieldInitializers(code, classWriter, initializedFields);
        }
        compiler.getStatementProcessor().generate(
                code, classWriter, stmts.subList(callIndex + 1, stmts.size()), returnTypeInfo);
        int accessFlags = MemberAccess.of(constructor.getAccessibility()).getAccessFlag();
        MethodGenerationUtils.addMethod(compiler, classWriter, code,
                MethodGenerationUtils.getAccessFlags(accessFlags, pats), ConstantJavaMethod.METHOD_INIT,
                MethodGenerationUtils.getDescriptor(compiler, pats, returnTypeInfo), constructor);
        MethodGenerationUtils.generateOverloads(compiler, classWriter, pats, returnTypeInfo, accessFlags,
                ConstantJavaMethod.METHOD_INIT, declaredDescriptors, constructor);
    }

    private void generateConstructors(ClassWriter classWriter, Swc4jAstClass clazz, JavaTypeInfo typeInfo)
            throws Swc4jByteCodeCompilerException {
        List<FieldInfo> initializedFields = typeInfo.getFields().values().stream()
                .filter(fieldInfo -> !fieldInfo.isStatic() && fieldInfo.initializer().isPresent()).toList();
        List<Swc4jAstConstructor> constructors = new ArrayList<>();
        Set<String> declaredDescriptors = new HashSet<>();
        for (ISwc4jAstClassMember member : clazz.getBody()) {
            if (member instanceof Swc4jAstConstructor constructor && constructor.getBody().isPresent()) {
                constructors.add(constructor);
                String descriptor = MethodGenerationUtils.getDescriptor(
                        compiler, getConstructorPats(constructor), getVoidTypeInfo(constructor));
                declaredDescriptors.add(descriptor.substring(0, descriptor.indexOf(')') + 1));
            }
        }
        for (Swc4jAstConstructor constructor : constructors) {
            generateConstructor(classWriter, constructor, typeInfo, initializedFields, declaredDescriptors);
        }
        if (constructors.isEmpty()) {
            generateImplicitConstructors(classWriter, clazz, typeInfo, initializedFields);
        }
    }

    private void generateFieldInitializers(CodeBuilder code, ClassWriter classWriter, List<FieldInfo> fieldInfos)
            throws Swc4jByteCodeCompilerException {
        for (FieldInfo fieldInfo : fieldInfos) {
            code.aload(0);
            compiler.getExpressionProcessor().generateValue(
                    code, classWriter, fieldInfo.initializer().get(), fieldInfo.descriptor());
            code.putfield(getFieldRef(classWriter, fieldInfo));
        }
    }

    private void generateFields(ClassWriter classWriter, JavaTypeInfo typeInfo) {
        for (FieldInfo fieldInfo : typeInfo.getFields().values()) {
            classWriter.addField(
                    fieldInfo.access().getAccessFlag() | (fieldInfo.isStatic() ? MethodGenerationUtils.ACC_STATIC : 0),
                    fieldInfo.name(), fieldInfo.descriptor());
        }
    }

    /**
     * Generate the constructors of a class that declares none. As in TypeScript, the class has the constructors of
     * its superclass.
     */
    private void generateImplicitConstructors(
            ClassWriter classWriter,
            Swc4jAstClass clazz,
            JavaTypeInfo typeInfo,
            List<FieldInfo> initializedFields) throws Swc4jByteCodeCompilerException {
        String superClass = ClassHierarchyUtils.getSuperClass(compiler, typeInfo.getInternalName());
        List<MethodInfo> constructors = typeInfo.getMethodOverloads(ConstantJavaMethod.METHOD_INIT);
        if (constructors.isEmpty()) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), clazz,
                    "The superclass " + superClass.replace('/', '.') + " has no accessible constructor");
        }
        for (MethodInfo constructor : constructors) {
            compiler.getMemory().resetCompilationContext(false);
            CompilationContext context = compiler.getMemory().getCompilationContext();
            CodeBuilder code = MethodGenerationUtils.createCodeBuilder(compiler, classWriter);
            code.aload(0);
            for (String type : ScoreUtils.parseParameterDescriptors(constructor.descriptor())) {
                CodeGeneratorUtils.loadParameter(code, context.getLocalVariableTable().allocateTemporary(type), type);
            }
            code.invokespecial(classWriter.getConstantPool().addMethodRef(
                    superClass, ConstantJavaMethod.METHOD_INIT, constructor.descriptor()));
            generateFieldInitializers(code, classWriter, initializedFields);
            MethodGenerationUtils.addMethod(compiler, classWriter, code,
                    MethodGenerationUtils.ACC_PUBLIC | (constructor.isVarArgs() ? MethodGenerationUtils.ACC_VARARGS : 0),
                    ConstantJavaMethod.METHOD_INIT, constructor.descriptor(), clazz);
        }
    }

    private void generateStaticInitializer(ClassWriter classWriter, Swc4jAstClass clazz, JavaTypeInfo typeInfo)
            throws Swc4jByteCodeCompilerException {
        compiler.getMemory().resetCompilationContext(true);
        CodeBuilder code = MethodGenerationUtils.createCodeBuilder(compiler, classWriter);
        boolean hasCode = false;
        for (ISwc4jAstClassMember member : clazz.getBody()) {
            if (member instanceof Swc4jAstStaticBlock staticBlock) {
                compiler.getMemory().getCompilationContext().setSharedDeclarations(
                        BindingAnalyzer.findSharedDeclarations(List.of(), staticBlock.getBody()));
                compiler.getVariableAnalyzer().analyzeVariableDeclarations(staticBlock.getBody());
                compiler.getStatementProcessor().generate(
                        code, classWriter, staticBlock.getBody(), getVoidTypeInfo(staticBlock));
                hasCode = true;
                if (!code.isReachable()) {
                    break;
                }
                continue;
            }
            FieldInfo fieldInfo = getDeclaredField(member, typeInfo);
            if (fieldInfo != null && fieldInfo.isStatic() && fieldInfo.initializer().isPresent()) {
                compiler.getMemory().getCompilationContext().setSharedDeclarations(
                        BindingAnalyzer.findSharedDeclarations(List.of(), fieldInfo.initializer().get()));
                compiler.getExpressionProcessor().generateValue(
                        code, classWriter, fieldInfo.initializer().get(), fieldInfo.descriptor());
                code.putstatic(getFieldRef(classWriter, fieldInfo));
                hasCode = true;
            }
        }
        boolean hasTemplates = !compiler.getMemory().getScopedTemplateCacheRegistry().getCurrentCaches().isEmpty();
        String methodName = METHOD_CLASS_INIT;
        if (hasCode) {
            // The templates have to exist before the initializers of the program use them
            methodName = hasTemplates ? "$staticInit" : METHOD_CLASS_INIT;
            MethodGenerationUtils.addMethod(compiler, classWriter, code,
                    hasTemplates ? ACC_PRIVATE_STATIC_SYNTHETIC : MethodGenerationUtils.ACC_STATIC,
                    methodName, "()V", clazz);
        }
        if (hasTemplates) {
            generateTemplateCaches(classWriter, clazz, hasCode ? methodName : null);
        }
    }

    private void generateSuperCall(CodeBuilder code, ClassWriter classWriter, Swc4jAstConstructor constructor)
            throws Swc4jByteCodeCompilerException {
        String superClass = ClassHierarchyUtils.getSuperClass(compiler, classWriter.getClassName());
        MemberResolver.ResolvedMethod superConstructor = ClassHierarchyUtils.isKnown(compiler, superClass)
                ? compiler.getMemberResolver().findConstructor(constructor, superClass, List.of())
                : CallUtils.findConstructor(compiler, constructor, superClass, List.of(), List.of());
        if (superConstructor == null) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), constructor,
                    "The constructor has to call super(), because " + superClass.replace('/', '.')
                            + " has no constructor without parameters");
        }
        code.aload(0);
        CallUtils.generateCall(compiler, code, classWriter, List.of(), List.of(), superConstructor);
    }

    /**
     * Generate the fields for the strings of the tagged templates and the static initializer that fills them.
     *
     * @param classWriter    the class writer
     * @param ast            the AST node to report an error at
     * @param initMethodName the static method to call after the fields are filled, or null
     * @throws Swc4jByteCodeCompilerException if the initializer cannot be generated
     */
    public void generateTemplateCaches(ClassWriter classWriter, ISwc4jAst ast, String initMethodName)
            throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        String internalName = classWriter.getClassName();
        String templateStringsArrayClass = TEMPLATE_STRINGS_ARRAY.substring(1, TEMPLATE_STRINGS_ARRAY.length() - 1);
        compiler.getMemory().resetCompilationContext(true);
        CodeBuilder code = MethodGenerationUtils.createCodeBuilder(compiler, classWriter);
        for (ScopedTemplateCacheRegistry.TemplateCacheEntry cache :
                compiler.getMemory().getScopedTemplateCacheRegistry().getCurrentCaches()) {
            String rawFieldName = cache.fieldName() + "$raw";
            classWriter.addField(
                    ACC_PRIVATE_STATIC_FINAL_SYNTHETIC, cache.fieldName(), ConstantJavaType.ARRAY_LJAVA_LANG_STRING);
            classWriter.addField(ACC_PRIVATE_STATIC_FINAL_SYNTHETIC, rawFieldName, TEMPLATE_STRINGS_ARRAY);
            int cookedFieldRef = cp.addFieldRef(
                    internalName, cache.fieldName(), ConstantJavaType.ARRAY_LJAVA_LANG_STRING);
            generateStringArray(code, classWriter, cache.cooked());
            code.putstatic(cookedFieldRef);
            code.newInstance(cp.addClass(templateStringsArrayClass));
            code.dup();
            code.getstatic(cookedFieldRef);
            generateStringArray(code, classWriter, cache.raw());
            code.invokespecial(cp.addMethodRef(templateStringsArrayClass, ConstantJavaMethod.METHOD_INIT,
                    "([Ljava/lang/String;[Ljava/lang/String;)V"));
            code.putstatic(cp.addFieldRef(internalName, rawFieldName, TEMPLATE_STRINGS_ARRAY));
        }
        if (initMethodName != null) {
            code.invokestatic(cp.addMethodRef(internalName, initMethodName, "()V"));
        }
        MethodGenerationUtils.addMethod(
                compiler, classWriter, code, MethodGenerationUtils.ACC_STATIC, METHOD_CLASS_INIT, "()V", ast);
    }

    private List<ISwc4jAstPat> getConstructorPats(Swc4jAstConstructor constructor) throws Swc4jByteCodeCompilerException {
        List<ISwc4jAstPat> pats = new ArrayList<>();
        for (ISwc4jAstParamOrTsParamProp param : constructor.getParams()) {
            pats.add(CodeGeneratorUtils.getConstructorPat(compiler, param));
        }
        return pats;
    }

    private String getInterfaceName(ISwc4jAstExpr expr) {
        String qualifiedName = AstUtils.extractQualifiedName(expr);
        if (qualifiedName == null) {
            return null;
        }
        JavaTypeInfo typeInfo = compiler.getMemory().resolveJavaType(qualifiedName);
        if (typeInfo != null) {
            return typeInfo.getInternalName();
        }
        String resolvedName = compiler.getMemory().getScopedTypeAliasRegistry().resolve(qualifiedName);
        return (resolvedName == null ? qualifiedName : resolvedName).replace('.', '/');
    }

    private ReturnTypeInfo getVoidTypeInfo(ISwc4jAst ast) throws Swc4jByteCodeCompilerException {
        return ReturnTypeInfo.of(getSourceCode(), ast, ConstantJavaType.ABBR_VOID);
    }

    private record ParameterProperty(FieldInfo fieldInfo, int slot, String type) {
    }
}
