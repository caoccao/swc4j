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
import com.caoccao.swc4j.ast.expr.Swc4jAstThisExpr;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAst;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstClassMember;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstParamOrTsParamProp;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstPat;
import com.caoccao.swc4j.ast.interfaces.ISwc4jAstStmt;
import com.caoccao.swc4j.ast.stmt.Swc4jAstClassDecl;
import com.caoccao.swc4j.ast.ts.Swc4jAstTsParamProp;
import com.caoccao.swc4j.compiler.ByteCodeCompiler;
import com.caoccao.swc4j.compiler.asm.ClassWriter;
import com.caoccao.swc4j.compiler.asm.CodeBuilder;
import com.caoccao.swc4j.compiler.constants.ConstantJavaDescriptor;
import com.caoccao.swc4j.compiler.constants.ConstantJavaMethod;
import com.caoccao.swc4j.compiler.constants.ConstantJavaType;
import com.caoccao.swc4j.compiler.jdk17.BindingAnalyzer;
import com.caoccao.swc4j.compiler.jdk17.GenericTypeInfo;
import com.caoccao.swc4j.compiler.jdk17.LocalVariableTable;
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
import java.util.Arrays;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

/**
 * Processes class definitions, generating bytecode for class files.
 */
public final class ClassProcessor extends BaseAstProcessor<Swc4jAstClassDecl> {
    private static final int ACC_PRIVATE_FINAL_SYNTHETIC = 0x1012;
    private static final int ACC_PRIVATE_STATIC_FINAL_SYNTHETIC = 0x101A;
    private static final int ACC_PRIVATE_STATIC_SYNTHETIC = 0x100A;
    private static final String METHOD_CLASS_INIT = "<clinit>";
    private static final String METHOD_STATIC_INIT = "$staticInit";
    private static final int ACC_PRIVATE_SYNTHETIC = 0x1002;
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

    private static String getConstructorDescriptor(String descriptor, List<CapturedVariable> capturedVariables) {
        StringBuilder types = new StringBuilder();
        capturedVariables.forEach(capturedVariable -> types.append(capturedVariable.type()));
        return descriptor.replace(")", types + ")");
    }

    private static int getFieldRef(ClassWriter classWriter, FieldInfo fieldInfo) {
        return classWriter.getConstantPool().addFieldRef(
                classWriter.getClassName(), fieldInfo.name(), fieldInfo.descriptor());
    }

    /**
     * Add the static initializer of a class. The cached templates are initialized first, because the initializers can
     * use them.
     *
     * @param classWriter the class writer
     * @param ast         the class for messages
     * @param code        the initializers in the current compilation context
     * @param hasCode     true if there are initializers
     * @return true if the class has cached templates, which need a static initializer of their own
     * @throws Swc4jByteCodeCompilerException if the method cannot be generated
     */
    public boolean addStaticInitializer(ClassWriter classWriter, ISwc4jAst ast, CodeBuilder code, boolean hasCode)
            throws Swc4jByteCodeCompilerException {
        boolean hasTemplates = !compiler.getMemory().getScopedTemplateCacheRegistry().getCurrentCaches().isEmpty();
        String methodName = hasTemplates ? METHOD_STATIC_INIT : METHOD_CLASS_INIT;
        if (hasCode) {
            MethodGenerationUtils.addMethod(compiler, classWriter, code,
                    hasTemplates ? ACC_PRIVATE_STATIC_SYNTHETIC : MethodGenerationUtils.ACC_STATIC,
                    methodName, "()V", ast);
        }
        if (hasTemplates) {
            generateTemplateCaches(classWriter, ast, hasCode ? methodName : null);
        }
        return hasTemplates;
    }

    @Override
    public void generate(
            CodeBuilder code,
            ClassWriter classWriter,
            Swc4jAstClassDecl classDecl,
            ReturnTypeInfo returnTypeInfo) throws Swc4jByteCodeCompilerException {
        String currentPackage = compiler.getMemory().getScopedPackage().getCurrentPackage();
        String className = classDecl.getIdent().getSym();
        String internalName = (currentPackage.isEmpty() ? className : currentPackage + "." + className).replace('.', '/');
        generateClass(classDecl.getClazz(),
                compiler.getMemory().getScopedJavaTypeRegistry().resolveByInternalName(internalName));
    }

    private void generateAbstractAccessors(ClassWriter classWriter, Swc4jAstClassProp classProp, JavaTypeInfo typeInfo) {
        PropertyInfo propertyInfo = typeInfo.getProperty(AstUtils.extractPropertyName(classProp.getKey()));
        for (MethodInfo methodInfo : Arrays.asList(propertyInfo.getter(), propertyInfo.setter())) {
            if (methodInfo != null) {
                classWriter.addAbstractMethod(MethodGenerationUtils.ACC_ABSTRACT | methodInfo.access().getAccessFlag(),
                        methodInfo.methodName(), methodInfo.descriptor());
            }
        }
    }

    /**
     * Store the variables around a class expression before the constructor of the superclass runs, because it can call a
     * method that uses them.
     */
    private void generateCapturedFields(
            CodeBuilder code, ClassWriter classWriter, List<CapturedVariable> capturedVariables) {
        for (CapturedVariable capturedVariable : capturedVariables) {
            code.aload(0);
            VariableUtils.resolveCapture(compiler, code, classWriter, capturedVariable.name());
            code.putfield(classWriter.getConstantPool().addFieldRef(
                    classWriter.getClassName(), capturedVariable.fieldName(), capturedVariable.type()));
        }
    }

    /**
     * Generate a class whose members are collected already.
     *
     * @param clazz    the class
     * @param typeInfo the type info of the class
     * @throws Swc4jByteCodeCompilerException if a member cannot be generated
     */
    public void generateClass(Swc4jAstClass clazz, JavaTypeInfo typeInfo) throws Swc4jByteCodeCompilerException {
        String internalName = typeInfo.getInternalName();
        ClassWriter classWriter =
                new ClassWriter(internalName, ClassHierarchyUtils.getSuperClass(compiler, internalName));
        typeInfo.getParentTypeInfos().stream().filter(JavaTypeInfo::isInterface)
                .map(JavaTypeInfo::getInternalName).forEach(classWriter::addInterface);
        if (clazz.isAbstract()) {
            classWriter.setAccessFlags(0x0421); // ACC_PUBLIC | ACC_SUPER | ACC_ABSTRACT
        }
        CompilationContext context = compiler.getMemory().getCompilationContext();
        ScopedTemplateCacheRegistry templateCacheRegistry = compiler.getMemory().getScopedTemplateCacheRegistry();
        TypeParameterScope typeParameterScope = clazz.getTypeParams().map(TypeParameterScope::fromDecl).orElse(null);
        // A method can contain a class expression, so the state of the outer class has to be restored
        context.pushClass(internalName);
        compiler.getMemory().getClassWriters().put(internalName, classWriter);
        templateCacheRegistry.enterScope();
        context.pushTypeParameterScope(typeParameterScope);
        try {
            generateConstructors(classWriter, clazz, typeInfo);
            for (ISwc4jAstClassMember member : clazz.getBody()) {
                if (member instanceof Swc4jAstClassMethod classMethod) {
                    compiler.getClassMethodProcessor().generate(null, classWriter, classMethod, null);
                } else if (member instanceof Swc4jAstPrivateMethod privateMethod) {
                    compiler.getPrivateMethodProcessor().generate(null, classWriter, privateMethod, null);
                } else if (member instanceof Swc4jAstClassProp classProp && classProp.isAbstract()) {
                    generateAbstractAccessors(classWriter, classProp, typeInfo);
                }
            }
            bridgeMethodProcessor.generate(classWriter, clazz, clazz.isAbstract(), typeInfo);
            if (typeInfo.getIndexTypeInfo() != null) {
                generateIndexedMembers(classWriter, clazz);
            }
            boolean hasTemplates = generateStaticInitializer(classWriter, clazz, typeInfo);
            generateFields(classWriter, typeInfo, hasTemplates);
            compiler.getMemory().addByteCode(internalName, classWriter.toByteArray(), clazz);
        } catch (IOException | IllegalStateException e) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), clazz,
                    "Failed to generate bytecode for class " + internalName.replace('/', '.') + ": " + e.getMessage(), e);
        } finally {
            templateCacheRegistry.exitScope();
            if (typeParameterScope != null && !typeParameterScope.isEmpty()) {
                context.popTypeParameterScope();
            }
            compiler.getMemory().getClassWriters().remove(internalName);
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
        List<GenericTypeInfo.ElementType> types = new ArrayList<>();
        for (ISwc4jAstPat pat : pats) {
            types.add(compiler.getTypeResolver().extractParameterElementType(pat));
        }
        List<CapturedVariable> capturedVariables = typeInfo.getCapturedVariables();
        compiler.getMemory().resetCompilationContext(false);
        CompilationContext context = compiler.getMemory().getCompilationContext();
        context.setConstructor(true);
        context.setSharedDeclarations(BindingAnalyzer.findSharedDeclarations(pats, functionBody));
        CodeBuilder code = MethodGenerationUtils.createCodeBuilder(compiler, classWriter);
        LineNumberUtils.setLineNumber(compiler, code, constructor);
        int[] slots = compiler.getVariableAnalyzer().analyzeParameters(pats, types, capturedVariables);
        int callIndex = ConstructorUtils.findTopLevelCall(functionBody.getStmts());
        boolean isDelegating = callIndex >= 0
                && ConstructorUtils.getCallee(functionBody.getStmts().get(callIndex)) instanceof Swc4jAstThisExpr;
        if (!isDelegating) {
            generateCapturedFields(code, classWriter, capturedVariables);
        }
        List<ParameterProperty> parameterProperties = new ArrayList<>();
        for (int i = 0; i < pats.size(); i++) {
            if (constructor.getParams().get(i) instanceof Swc4jAstTsParamProp tsParamProp) {
                String name = compiler.getTypeResolver().extractParameterName(pats.get(i));
                if (name == null || name.isEmpty()) {
                    throw new Swc4jByteCodeCompilerException(getSourceCode(), tsParamProp,
                            "Unsupported constructor parameter property pattern");
                }
                parameterProperties.add(
                        new ParameterProperty(typeInfo.getField(name), slots[i], types.get(i).type()));
            }
        }
        compiler.getVariableAnalyzer().analyzeVariableDeclarations(functionBody.getStmts());
        MethodGenerationUtils.generateParameterNames(compiler, code, classWriter, pats, slots);
        MethodGenerationUtils.generateHoistedVariables(compiler, code, classWriter);
        ReturnTypeInfo returnTypeInfo = getVoidTypeInfo(constructor);
        List<ISwc4jAstStmt> stmts = functionBody.getStmts();
        if (callIndex < 0) {
            if (!ConstructorUtils.hasConstructorCall(functionBody)) {
                generateSuperCall(code, classWriter, constructor);
            } else if (!parameterProperties.isEmpty() || !initializedFields.isEmpty()) {
                // The fields are initialized directly after the call
                throw new Swc4jByteCodeCompilerException(getSourceCode(), constructor, "The call of super() has to be a "
                        + "statement at the top level of the constructor, because the class initializes fields");
            }
        } else {
            compiler.getStatementProcessor().generate(
                    code, classWriter, stmts.subList(0, callIndex + 1), returnTypeInfo);
        }
        for (ParameterProperty parameterProperty : parameterProperties) {
            FieldInfo fieldInfo = parameterProperty.fieldInfo();
            code.aload(0);
            CodeGeneratorUtils.loadParameter(code, parameterProperty.slot(), parameterProperty.type());
            ValueConversionUtils.convert(compiler, code, classWriter, constructor,
                    parameterProperty.type(), fieldInfo.descriptor());
            generateFieldStore(code, classWriter, constructor, fieldInfo);
        }
        // A constructor that calls this(...) leaves the initializers to the other constructor
        if (!isDelegating) {
            generateFieldInitializers(code, classWriter, initializedFields);
        }
        compiler.getStatementProcessor().generate(
                code, classWriter, stmts.subList(callIndex + 1, stmts.size()), returnTypeInfo);
        ConstructorUtils.checkInitialized(compiler, code, constructor);
        int accessFlags = MemberAccess.of(constructor.getAccessibility()).getAccessFlag();
        MethodGenerationUtils.addMethod(compiler, classWriter, code,
                MethodGenerationUtils.getAccessFlags(accessFlags, pats), ConstantJavaMethod.METHOD_INIT,
                getConstructorDescriptor(
                        MethodGenerationUtils.getDescriptor(compiler, pats, returnTypeInfo), capturedVariables), constructor);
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

    /**
     * Initialize the fields of an instance. The scope of an initializer is the class, so it does not see the
     * parameters and the variables of the constructor.
     */
    private void generateFieldInitializers(CodeBuilder code, ClassWriter classWriter, List<FieldInfo> fieldInfos)
            throws Swc4jByteCodeCompilerException {
        LocalVariableTable localVariableTable =
                compiler.getMemory().getCompilationContext().getLocalVariableTable();
        LocalVariableTable.Scopes constructorScopes = localVariableTable.getScopes();
        localVariableTable.setScopes(LocalVariableTable.Scopes.empty());
        for (FieldInfo fieldInfo : fieldInfos) {
            LineNumberUtils.setLineNumber(compiler, code, fieldInfo.initializer().get());
            code.aload(0);
            compiler.getExpressionProcessor().generateValue(code, classWriter, fieldInfo.initializer().get(),
                    fieldInfo.descriptor(), fieldInfo.genericTypeInfo());
            generateFieldStore(code, classWriter, fieldInfo.initializer().get(), fieldInfo);
        }
        localVariableTable.setScopes(constructorScopes);
    }

    /**
     * Store the value of a field. A field that a superclass declares, too, is a field of the superclass.
     */
    private void generateFieldStore(CodeBuilder code, ClassWriter classWriter, ISwc4jAst ast, FieldInfo fieldInfo)
            throws Swc4jByteCodeCompilerException {
        MemberResolver.ResolvedField field =
                new MemberResolver.ResolvedField(classWriter.getClassName(), fieldInfo).getStoredField();
        ValueConversionUtils.convert(
                compiler, code, classWriter, ast, fieldInfo.descriptor(), field.fieldInfo().descriptor());
        code.putfield(classWriter.getConstantPool().addFieldRef(
                field.owner(), field.fieldInfo().name(), field.fieldInfo().descriptor()));
    }

    private void generateFields(ClassWriter classWriter, JavaTypeInfo typeInfo, boolean hasTemplates) {
        for (FieldInfo fieldInfo : typeInfo.getFields().values()) {
            if (fieldInfo.inheritedField() != null) {
                // The instance has the field of the superclass
                continue;
            }
            // The static initializer calls another method if there are templates, and a subclass can set the field again
            boolean isFinal = fieldInfo.isReadonly() && !(fieldInfo.isStatic() && hasTemplates)
                    && !typeInfo.isRedeclaredField(fieldInfo.name());
            classWriter.addField(
                    fieldInfo.access().getAccessFlag() | (fieldInfo.isStatic() ? MethodGenerationUtils.ACC_STATIC : 0)
                            | (isFinal ? MethodGenerationUtils.ACC_FINAL : 0),
                    fieldInfo.name(), fieldInfo.descriptor());
        }
        for (CapturedVariable capturedVariable : typeInfo.getCapturedVariables()) {
            classWriter.addField(
                    ACC_PRIVATE_FINAL_SYNTHETIC, capturedVariable.fieldName(), capturedVariable.type());
        }
    }

    private void generateImplicitConstructor(
            ClassWriter classWriter,
            Swc4jAstClass clazz,
            JavaTypeInfo typeInfo,
            List<FieldInfo> initializedFields,
            String superClass,
            String descriptor,
            boolean isVarArgs) throws Swc4jByteCodeCompilerException {
        compiler.getMemory().resetCompilationContext(false);
        CompilationContext context = compiler.getMemory().getCompilationContext();
        context.setConstructor(true);
        LocalVariableTable localVariableTable = context.getLocalVariableTable();
        List<CapturedVariable> capturedVariables = typeInfo.getCapturedVariables();
        CodeBuilder code = MethodGenerationUtils.createCodeBuilder(compiler, classWriter);
        LineNumberUtils.setLineNumber(compiler, code, clazz);
        List<String> types = ScoreUtils.parseParameterDescriptors(descriptor);
        int[] slots = types.stream().mapToInt(localVariableTable::allocateTemporary).toArray();
        MethodGenerationUtils.declareCapturedVariables(compiler, capturedVariables);
        generateCapturedFields(code, classWriter, capturedVariables);
        code.aload(0);
        for (int i = 0; i < slots.length; i++) {
            CodeGeneratorUtils.loadParameter(code, slots[i], types.get(i));
        }
        code.invokespecial(classWriter.getConstantPool().addMethodRef(
                superClass, ConstantJavaMethod.METHOD_INIT, descriptor));
        generateFieldInitializers(code, classWriter, initializedFields);
        MethodGenerationUtils.addMethod(compiler, classWriter, code,
                MethodGenerationUtils.ACC_PUBLIC | (isVarArgs ? MethodGenerationUtils.ACC_VARARGS : 0),
                ConstantJavaMethod.METHOD_INIT, getConstructorDescriptor(descriptor, capturedVariables), clazz);
    }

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
            generateImplicitConstructor(classWriter, clazz, typeInfo, initializedFields, superClass,
                    constructor.descriptor(), constructor.isVarArgs());
            if (constructor.signature().hasInnerDefaultParameter()) {
                generateImplicitConstructor(classWriter, clazz, typeInfo, initializedFields, superClass,
                        constructor.descriptor().replace(")", DefaultMaskUtils.getMaskedParameters(true,
                                ScoreUtils.parseParameterDescriptors(constructor.descriptor()).size()) + ")"), false);
            }
        }
    }

    /**
     * Generate the map of the members that an index signature allows. It is created as soon as it is needed.
     */
    private void generateIndexedMembers(ClassWriter classWriter, Swc4jAstClass clazz)
            throws Swc4jByteCodeCompilerException {
        var cp = classWriter.getConstantPool();
        String fieldName = "$members";
        String type = ConstantJavaType.LJAVA_UTIL_MAP;
        classWriter.addInterface("com/caoccao/swc4j/compiler/jdk17/ast/utils/IndexedValue");
        classWriter.addField(ACC_PRIVATE_SYNTHETIC, fieldName, type);
        int fieldRef = cp.addFieldRef(classWriter.getClassName(), fieldName, type);
        CodeBuilder code = new CodeBuilder();
        code.aload(0);
        code.getfield(fieldRef);
        List<Integer> presentBranches = List.of(code.getCurrentOffset());
        code.ifnonnull(0);
        code.aload(0);
        code.newInstance(cp.addClass(ConstantJavaType.JAVA_UTIL_LINKEDHASHMAP));
        code.dup();
        code.invokespecial(cp.addMethodRef(ConstantJavaType.JAVA_UTIL_LINKEDHASHMAP,
                ConstantJavaMethod.METHOD_INIT, ConstantJavaDescriptor.__V));
        code.putfield(fieldRef);
        CodeGeneratorUtils.patchBranches(code, presentBranches);
        code.aload(0);
        code.getfield(fieldRef);
        code.areturn();
        MethodGenerationUtils.addMethod(compiler, classWriter, code,
                MethodGenerationUtils.ACC_PUBLIC | MethodGenerationUtils.ACC_SYNTHETIC,
                "getIndexedMembers", "()" + type, clazz, null);
    }

    /**
     * Generate the initializers of the static fields and the static blocks in source order.
     *
     * @return true if the class has cached templates, which need a static initializer of their own
     */
    private boolean generateStaticInitializer(ClassWriter classWriter, Swc4jAstClass clazz, JavaTypeInfo typeInfo)
            throws Swc4jByteCodeCompilerException {
        compiler.getMemory().resetCompilationContext(true);
        CompilationContext context = compiler.getMemory().getCompilationContext();
        context.setConstructor(true);
        CodeBuilder code = MethodGenerationUtils.createCodeBuilder(compiler, classWriter);
        boolean hasCode = false;
        for (ISwc4jAstClassMember member : clazz.getBody()) {
            if (!code.isReachable()) {
                break;
            }
            if (member instanceof Swc4jAstStaticBlock staticBlock) {
                // Each block is a function of its own, so a var does not leave it
                LocalVariableTable localVariableTable = context.getLocalVariableTable();
                LocalVariableTable.Scopes outerScopes = localVariableTable.enterFunctionScope();
                context.setSharedDeclarations(
                        BindingAnalyzer.findSharedDeclarations(List.of(), staticBlock.getBody()));
                List<ISwc4jAstStmt> stmts = staticBlock.getBody().getStmts();
                compiler.getVariableAnalyzer().analyzeVariableDeclarations(stmts);
                MethodGenerationUtils.generateBody(compiler, code, classWriter, stmts, getVoidTypeInfo(staticBlock));
                localVariableTable.exitFunctionScope(outerScopes);
                hasCode = true;
                continue;
            }
            FieldInfo fieldInfo = member instanceof Swc4jAstClassProp classProp
                    ? typeInfo.getField(AstUtils.extractPropertyName(classProp.getKey()))
                    : member instanceof Swc4jAstPrivateProp privateProp
                    ? typeInfo.getField(MemberResolver.getPrivateName(privateProp.getKey().getName())) : null;
            if (fieldInfo != null && fieldInfo.isStatic() && fieldInfo.initializer().isPresent()) {
                LineNumberUtils.setLineNumber(compiler, code, fieldInfo.initializer().get());
                compiler.getExpressionProcessor().generateValue(code, classWriter, fieldInfo.initializer().get(),
                        fieldInfo.descriptor(), fieldInfo.genericTypeInfo());
                code.putstatic(getFieldRef(classWriter, fieldInfo));
                hasCode = true;
            }
        }
        return addStaticInitializer(classWriter, clazz, code, hasCode);
    }

    private void generateSuperCall(CodeBuilder code, ClassWriter classWriter, Swc4jAstConstructor constructor)
            throws Swc4jByteCodeCompilerException {
        String superClass = ClassHierarchyUtils.getSuperClass(compiler, classWriter.getClassName());
        MemberResolver.ResolvedMethod superConstructor =
                compiler.getMemberResolver().findConstructor(constructor, superClass, List.of(), true);
        if (superConstructor == null) {
            throw new Swc4jByteCodeCompilerException(getSourceCode(), constructor,
                    "The constructor has to call super(), because " + superClass.replace('/', '.')
                            + " has no constructor without parameters");
        }
        code.aload(0);
        CallUtils.generateCall(compiler, code, classWriter, constructor, List.of(), superConstructor, Map.of());
    }

    private void generateTemplateCaches(ClassWriter classWriter, ISwc4jAst ast, String initMethodName)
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

    private ReturnTypeInfo getVoidTypeInfo(ISwc4jAst ast) throws Swc4jByteCodeCompilerException {
        return ReturnTypeInfo.of(getSourceCode(), ast, ConstantJavaType.ABBR_VOID);
    }

    private record ParameterProperty(FieldInfo fieldInfo, int slot, String type) {
    }
}
